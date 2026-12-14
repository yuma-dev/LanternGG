<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import {
    exportDiagnostics,
    getElevationStatus,
    getSettings,
    logOpenDir,
    logSetFilter,
    logStatus,
    restartElevated,
    setSettings,
    type LogStatus,
    type Settings,
  } from "../tauri";
  import { updater } from "../updater.svelte";
  import LogViewer from "./LogViewer.svelte";

  let { onClose }: { onClose: () => void } = $props();

  let logs = $state<LogStatus | null>(null);
  let logsOpen = $state(false);
  let exporting = $state(false);
  let exported = $state<string | null>(null);
  let diagErr = $state<string | null>(null);
  logStatus()
    .then((v) => (logs = v))
    .catch(() => {});

  // Goes through log_set_filter rather than the generic settings write: that command reloads the
  // live filter as well as persisting it, so turning on Verbose takes effect immediately instead
  // of at the next start. Restarting to raise the log level is how you lose the repro.
  async function setLevel(val: string) {
    if (!s) return;
    diagErr = null;
    saving = true;
    try {
      await logSetFilter(val);
      s = { ...s, logFilter: val };
      logs = await logStatus();
    } catch (e) {
      diagErr = String(e);
    } finally {
      saving = false;
    }
  }

  // One button instead of a conversation. Collecting a log used to mean telling someone, over
  // chat, to open %APPDATA%\gg.lantern.app\logs - a path that appeared in no UI string anywhere -
  // and pick the right file out of twenty.
  async function doExport() {
    exporting = true;
    diagErr = null;
    exported = null;
    try {
      exported = await exportDiagnostics();
    } catch (e) {
      diagErr = String(e);
    } finally {
      exporting = false;
    }
  }

  let s = $state<Settings | null>(null);
  let saving = $state(false);
  let version = $state("");
  let selfElevated = $state(false);
  let elevating = $state(false);
  let elevateErr = $state<string | null>(null);
  getVersion()
    .then((v) => (version = v))
    .catch(() => {});
  getElevationStatus()
    .then((st) => (selfElevated = st.selfElevated))
    .catch(() => {});

  getSettings()
    .then((v) => (s = v))
    .catch((e) => console.error("[settings] load failed", e));

  // Persist on every change (cheap; the file is tiny). Keeps the UI as the source of truth.
  async function set<K extends keyof Settings>(key: K, val: Settings[K]) {
    if (!s) return;
    s = { ...s, [key]: val };
    saving = true;
    try {
      await setSettings(s);
    } catch (e) {
      console.error("[settings] save failed", e);
    } finally {
      saving = false;
    }
  }

  // The admin toggle is special: turning it ON goes through restart_elevated (persists the
  // setting, then relaunches with a UAC prompt - a declined prompt rolls it back Rust-side).
  // Turning it OFF is a plain setting write; the next start is non-elevated.
  async function toggleAdmin() {
    if (!s) return;
    elevateErr = null;
    if (s.runAsAdmin) {
      await set("runAsAdmin", false);
      return;
    }
    if (selfElevated) {
      // Already elevated (e.g. user started us via right-click → admin): just remember it.
      await set("runAsAdmin", true);
      return;
    }
    elevating = true;
    try {
      await restartElevated(); // on success the app restarts
    } catch (e) {
      elevateErr = String(e);
    } finally {
      elevating = false;
    }
  }
</script>

{#snippet toggle(key: keyof Settings, label: string, desc: string, danger = false)}
  <button
    class="row"
    class:danger
    role="switch"
    aria-checked={!!s && !!s[key]}
    onclick={() => s && set(key, !s[key])}
  >
    <div class="rtext">
      <div class="rlabel">{label}</div>
      <div class="rdesc">{desc}</div>
    </div>
    <span class="sw" class:on={!!s && !!s[key]}><span class="knob"></span></span>
  </button>
{/snippet}

<div
  class="overlay"
  role="button"
  tabindex="-1"
  onclick={(e) => e.target === e.currentTarget && onClose()}
  onkeydown={(e) => e.key === "Escape" && onClose()}
>
  <div class="panel">
    <header>
      <h2>Settings</h2>
      <div class="hgap"></div>
      <span class="saved mono" class:show={saving}>saving…</span>
      <button class="x" onclick={onClose} aria-label="Close">✕</button>
    </header>

    {#if !s}
      <div class="loading mono">Loading…</div>
    {:else}
      <div class="body">
        <section>
          <div class="shead">
            <div class="stitle">Auto-import</div>
            <div class="ssub">What gets pushed to the client when you lock a champion.</div>
          </div>
          {@render toggle("autoApply", "Auto-apply on lock", "Automatically import the recommended build the moment you lock in.")}
          {@render toggle("importRunes", "Import runes", "Set the active rune page from the build.")}
          {@render toggle("importItems", "Import item set", "Write the build's item set so it's the one shown in the shop.")}
          {@render toggle("importSpells", "Import summoner spells", "Set your summoner spells in champ select.")}
        </section>

        <section>
          <div class="shead">
            <div class="stitle">Item sets</div>
            <div class="ssub">Ours already sorts to the top via priority. This is the guarantee + cleanup.</div>
          </div>
          {@render toggle(
            "clearOtherItemSets",
            "Clear all other item sets",
            "Delete every other app's item set (Blitz, OP.GG, your own) so ours is guaranteed focused. Destructive, so it's off by default.",
            true,
          )}
        </section>

        <section>
          <div class="shead">
            <div class="stitle">Overlay</div>
            <div class="ssub">The transparent overlay docked to the League client and the game.</div>
          </div>
          {@render toggle("overlayOnClient", "Overlay on the client", "Show the docked overlay over the lobby / champ select.")}
          {@render toggle("overlayInGame", "Overlay in-game", "Show augment chips and build modules during the match.")}
          {@render toggle("autoScanAugments", "Auto-detect augments", "Automatically scan the Arena augment screen (otherwise F8 only).")}
        </section>

        <section>
          <div class="shead">
            <div class="stitle">Privacy</div>
            <div class="ssub">What LanternGG sends to its own server. Details in PRIVACY.md on GitHub.</div>
          </div>
          {@render toggle(
            "playerCardsServer",
            "Player-card stats from the LanternGG server",
            "Sends the Riot IDs, teams and champions visible in your lobby or game to lantern.x.setsu.gg to fetch their recent stats. Off: cards use only your local match history.",
          )}
        </section>

        <section>
          <div class="shead">
            <div class="stitle">Administrator</div>
            <div class="ssub">
              Only needed if Riot Client / League itself runs as administrator. Windows then hides
              Tab and the game screen from normal apps, so the in-game overlay can't react.
            </div>
          </div>
          <button
            class="row"
            role="switch"
            aria-checked={!!s.runAsAdmin}
            disabled={elevating}
            onclick={toggleAdmin}
          >
            <div class="rtext">
              <div class="rlabel">
                Start as administrator
                {#if selfElevated}<span class="badge">elevated now</span>{/if}
              </div>
              <div class="rdesc">
                {elevating
                  ? "Waiting for the UAC prompt…"
                  : "Relaunches with a UAC prompt and remembers it for every start. Prefer removing \"Run as administrator\" from Riot Client if you can."}
              </div>
              {#if elevateErr}<div class="rerr">{elevateErr}</div>{/if}
            </div>
            <span class="sw" class:on={!!s.runAsAdmin}><span class="knob"></span></span>
          </button>
        </section>

        <section>
          <div class="shead">
            <div class="stitle">Diagnostics</div>
            <div class="ssub">
              Everything the app does is written to a log file. If something is wrong, export it
              and send it over - it answers most questions without any back and forth.
            </div>
          </div>
          <div class="upd">
            <div class="rtext">
              <div class="rlabel">
                Detail level
                {#if logs && logs.rateLimited > 0}
                  <span class="badge" title="Repeated lines collapsed by the rate limiter">
                    {logs.rateLimited} collapsed
                  </span>
                {/if}
              </div>
              <div class="rdesc">
                Normal is enough for most problems. Verbose records far more and is what to switch
                to when you are about to reproduce a bug.
              </div>
            </div>
            <div class="seg">
              {#each [["info", "Normal"], ["debug", "Verbose"], ["trace", "Everything"]] as [val, label] (val)}
                <button
                  class="segbtn"
                  class:on={s.logFilter === val}
                  onclick={() => setLevel(val)}>{label}</button
                >
              {/each}
            </div>
          </div>
          <div class="upd">
            <div class="rtext">
              <div class="rlabel">Log file</div>
              <div class="rdesc mono path">{logs?.file || "Loading…"}</div>
              {#if diagErr}<div class="rerr">{diagErr}</div>{/if}
              {#if exported}<div class="rok">Saved to {exported}</div>{/if}
            </div>
            <button class="upd-btn" onclick={() => (logsOpen = true)}>View logs</button>
            <button class="upd-btn" onclick={() => logOpenDir()}>Open folder</button>
            <button class="upd-btn cta" disabled={exporting} onclick={doExport}>
              {exporting ? "Exporting…" : "Export"}
            </button>
          </div>
        </section>

        <section>
          <div class="shead">
            <div class="stitle">Updates</div>
            <div class="ssub">LanternGG updates itself from GitHub: download, install, restart.</div>
          </div>
          <div class="upd">
            <div class="rtext">
              <div class="rlabel">
                {#if updater.status === "available"}
                  Update {updater.available?.version} available
                {:else if updater.status === "downloading"}
                  Downloading… {updater.total ? Math.round((updater.downloaded / updater.total) * 100) : 0}%
                {:else if updater.status === "installing"}
                  Restarting…
                {:else}
                  LanternGG {version}
                {/if}
              </div>
              <div class="rdesc">{updater.message ?? "Up to date as of last check."}</div>
            </div>
            {#if updater.status === "available"}
              <button class="upd-btn cta" disabled={updater.busy} onclick={() => updater.install()}>Update now</button>
            {:else}
              <button class="upd-btn" disabled={updater.busy} onclick={() => updater.check(false)}>
                {updater.status === "checking" ? "Checking…" : "Check for updates"}
              </button>
            {/if}
          </div>
        </section>
      </div>
    {/if}
  </div>
</div>

{#if logsOpen}
  <LogViewer onClose={() => (logsOpen = false)} />
{/if}

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(4, 6, 8, 0.72);
    backdrop-filter: blur(3px);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 8vh;
    z-index: 100;
    animation: fadein 0.12s ease;
  }
  .panel {
    width: 560px;
    max-width: 92vw;
    max-height: 80vh;
    display: flex;
    flex-direction: column;
    background: #0d1219;
    border: 1px solid var(--line-3);
    border-radius: 14px;
    box-shadow: var(--pop-shadow);
    overflow: hidden;
    animation: pop 0.16s var(--ease);
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 15px 16px;
    border-bottom: 1px solid var(--line-2);
  }
  header h2 {
    font-size: 15px;
    font-weight: 700;
    color: var(--text);
  }
  .hgap {
    flex: 1;
  }
  .saved {
    font-size: 11px;
    color: var(--green);
    opacity: 0;
    transition: opacity 0.15s;
  }
  .saved.show {
    opacity: 0.85;
  }
  .x {
    width: 28px;
    height: 28px;
    border-radius: 7px;
    color: var(--muted);
    font-size: 13px;
  }
  .x:hover {
    background: #1a212a;
    color: var(--text);
  }
  .loading {
    padding: 40px;
    text-align: center;
    color: var(--muted);
  }
  .body {
    overflow-y: auto;
    padding: 8px 16px 18px;
  }
  section {
    padding: 14px 0;
    border-bottom: 1px solid var(--line);
  }
  section:last-child {
    border-bottom: none;
  }
  .shead {
    margin-bottom: 8px;
  }
  .stitle {
    font-size: 12px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-2);
  }
  .ssub {
    font-size: 11.5px;
    color: var(--muted);
    margin-top: 2px;
    line-height: 1.4;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    text-align: left;
    padding: 9px 8px;
    border-radius: 9px;
    transition: background 0.1s;
  }
  .row:hover {
    background: #111720;
  }
  .rtext {
    flex: 1;
    min-width: 0;
  }
  .rlabel {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }
  .rdesc {
    font-size: 11.5px;
    color: var(--text-3);
    margin-top: 1px;
    line-height: 1.35;
  }
  .row.danger .rlabel {
    color: #ffb4ad;
  }
  .row:disabled {
    opacity: 0.65;
  }
  .badge {
    margin-left: 6px;
    font-size: 9.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: #ffd27a;
    border: 1px solid rgba(255, 210, 122, 0.45);
    border-radius: 999px;
    padding: 1px 7px;
    vertical-align: 1px;
  }
  .rerr {
    font-size: 11px;
    color: #e5616b;
    margin-top: 3px;
  }
  .rok {
    font-size: 11px;
    color: var(--green);
    margin-top: 3px;
    overflow-wrap: anywhere;
  }
  .path {
    overflow-wrap: anywhere;
    font-size: 10.5px;
  }
  .seg {
    flex: none;
    display: flex;
    border: 1px solid var(--line-3);
    border-radius: 8px;
    overflow: hidden;
  }
  .segbtn {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-3);
    padding: 6px 10px;
    border-right: 1px solid var(--line-3);
    transition:
      background 0.12s,
      color 0.12s;
  }
  .segbtn:last-child {
    border-right: none;
  }
  .segbtn:hover {
    color: var(--text);
  }
  .segbtn.on {
    background: rgba(63, 185, 130, 0.18);
    color: var(--green);
  }
  .sw {
    flex: none;
    width: 38px;
    height: 22px;
    border-radius: 11px;
    background: #232b35;
    border: 1px solid var(--line-3);
    position: relative;
    transition: background 0.14s;
  }
  .sw .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: #8794a4;
    transition:
      left 0.14s,
      background 0.14s;
  }
  .sw.on {
    background: rgba(63, 185, 130, 0.28);
    border-color: var(--green);
    box-shadow: 0 0 12px -4px var(--green-glow);
  }
  .sw.on .knob {
    left: 18px;
    background: var(--green);
  }
  .row.danger .sw.on {
    background: rgba(200, 49, 60, 0.28);
    border-color: #c8313c;
  }
  .row.danger .sw.on .knob {
    background: #e5616b;
  }
  .upd {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 9px 8px;
  }
  .upd-btn {
    flex: none;
    border: 1px solid var(--line-3);
    color: var(--text-2);
    font-size: 12.5px;
    font-weight: 600;
    padding: 8px 13px;
    border-radius: 8px;
    transition:
      border-color 0.12s,
      background 0.12s;
  }
  .upd-btn:hover:not(:disabled) {
    border-color: #2a3a4a;
    color: var(--text);
  }
  .upd-btn:disabled {
    opacity: 0.6;
  }
  .upd-btn.cta {
    background: var(--green);
    border-color: var(--green);
    color: #06120c;
  }
</style>
