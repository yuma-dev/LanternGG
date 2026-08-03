<script lang="ts">
  // Live tail of the app-wide log, so a problem can be seen while it is happening instead of
  // reconstructed afterwards from a file.
  //
  // The backend keeps the last ~2000 formatted lines in memory and only streams while this
  // component is mounted (log_viewer_set_open gates the pump), so an unopened viewer costs
  // nothing. Initial fill comes from the ring; everything after arrives in 200ms batches.
  import { onMount } from "svelte";
  import {
    logOpenDir,
    logSetFilter,
    logStatus,
    logTail,
    logViewerSetOpen,
    onLogLines,
    exportDiagnostics,
    type LogLine,
    type LogStatus,
  } from "../tauri";

  let { onClose }: { onClose: () => void } = $props();

  let lines = $state<LogLine[]>([]);
  let status = $state<LogStatus | null>(null);
  let filterText = $state(""); // client-side text search, not the backend level filter
  let levels = $state(new Set(["ERROR", "WARN", "INFO", "DEBUG", "TRACE"]));
  let follow = $state(true);
  let filterDraft = $state("");
  let filterErr = $state<string | null>(null);
  let busy = $state(false);
  let exported = $state<string | null>(null);
  let scroller: HTMLDivElement | null = $state(null);

  // Only keep what the backend ring keeps; an unbounded array here would defeat the point.
  const MAX_LINES = 2000;

  function levelOf(text: string): string {
    // Format is "<timestamp> <LEVEL> <thread> <target>: msg" - the level is the second field.
    const m = /^\S+\s+(ERROR|WARN|INFO|DEBUG|TRACE)\b/.exec(text);
    return m ? m[1] : "INFO";
  }

  const shown = $derived(
    lines.filter((l) => {
      if (!levels.has(levelOf(l.text))) return false;
      if (filterText && !l.text.toLowerCase().includes(filterText.toLowerCase())) return false;
      return true;
    }),
  );

  function append(incoming: LogLine[]) {
    if (incoming.length === 0) return;
    lines = [...lines, ...incoming].slice(-MAX_LINES);
    if (follow) queueMicrotask(() => scroller?.scrollTo({ top: scroller.scrollHeight }));
  }

  async function refreshStatus() {
    try {
      status = await logStatus();
      filterDraft = status.filter;
    } catch {
      // The viewer is a diagnostic; a failure to read status must not blank the lines.
    }
  }

  async function applyFilter() {
    filterErr = null;
    busy = true;
    try {
      await logSetFilter(filterDraft.trim());
      await refreshStatus();
    } catch (e) {
      // EnvFilter parse errors land here - show them rather than silently keeping the old level.
      filterErr = String(e);
    } finally {
      busy = false;
    }
  }

  async function doExport() {
    busy = true;
    exported = null;
    try {
      exported = await exportDiagnostics();
    } catch (e) {
      filterErr = String(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    let unlisten: (() => void) | null = null;
    void logViewerSetOpen(true);
    void refreshStatus();
    logTail()
      .then((p) => append(p.lines))
      .catch(() => {});
    onLogLines(append)
      .then((u) => (unlisten = u))
      .catch(() => {});
    return () => {
      unlisten?.();
      void logViewerSetOpen(false);
    };
  });
</script>

<div
  class="wrap"
  role="button"
  tabindex="-1"
  onclick={(e) => e.target === e.currentTarget && onClose()}
  onkeydown={(e) => e.key === "Escape" && onClose()}
>
  <div class="panel">
    <header>
      <h2>Logs</h2>
      <input class="search" placeholder="Search…" bind:value={filterText} />
      <div class="levels">
        {#each ["ERROR", "WARN", "INFO", "DEBUG", "TRACE"] as lvl (lvl)}
          <button
            class="lvl {lvl.toLowerCase()}"
            class:off={!levels.has(lvl)}
            onclick={() => {
              const next = new Set(levels);
              if (next.has(lvl)) next.delete(lvl);
              else next.add(lvl);
              levels = next;
            }}>{lvl}</button
          >
        {/each}
      </div>
      <button class="x" onclick={onClose} aria-label="Close">✕</button>
    </header>

    <div class="bar">
      <label class="fl" for="logfilter">Level</label>
      <input
        id="logfilter"
        class="filter mono"
        placeholder="info"
        bind:value={filterDraft}
        onkeydown={(e) => e.key === "Enter" && applyFilter()}
      />
      <button class="btn" disabled={busy} onclick={applyFilter}>Apply</button>
      <span class="hint mono">try: debug &nbsp;·&nbsp; overlay=trace,mh=debug</span>
      <div class="gap"></div>
      <label class="follow">
        <input type="checkbox" bind:checked={follow} /> Follow
      </label>
    </div>

    {#if filterErr}<div class="err">{filterErr}</div>{/if}

    <div class="log mono" bind:this={scroller}>
      {#each shown as l (l.seq)}
        <div class="line {levelOf(l.text).toLowerCase()}">{l.text}</div>
      {:else}
        <div class="empty">No lines match. Lower the level or clear the search.</div>
      {/each}
    </div>

    <footer>
      {#if status}
        <span class="mono path" title={status.file}>{status.file || "not writing to disk"}</span>
        {#if status.rateLimited > 0}
          <span class="mono warnpill" title="Events dropped by the per-callsite rate limiter">
            {status.rateLimited} rate-limited
          </span>
        {/if}
      {/if}
      <div class="gap"></div>
      {#if exported}<span class="ok mono" title={exported}>Exported</span>{/if}
      <button class="btn" disabled={busy} onclick={() => logOpenDir()}>Open folder</button>
      <button class="btn cta" disabled={busy} onclick={doExport}>Export diagnostics</button>
    </footer>
  </div>
</div>

<style>
  .wrap {
    position: fixed;
    inset: 0;
    background: rgba(4, 6, 8, 0.72);
    backdrop-filter: blur(3px);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 5vh;
    z-index: 110;
  }
  .panel {
    width: 1000px;
    max-width: 96vw;
    height: 86vh;
    display: flex;
    flex-direction: column;
    background: #0d1219;
    border: 1px solid var(--line-3);
    border-radius: 14px;
    box-shadow: 0 30px 80px rgba(0, 0, 0, 0.6);
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--line-2);
  }
  header h2 {
    font-size: 15px;
    font-weight: 700;
    color: var(--text);
  }
  .search,
  .filter {
    background: #0a0f15;
    border: 1px solid var(--line-3);
    border-radius: 7px;
    padding: 6px 9px;
    font-size: 12px;
    color: var(--text);
  }
  .search {
    flex: 1;
    max-width: 300px;
  }
  .filter {
    width: 230px;
  }
  .levels {
    display: flex;
    gap: 4px;
  }
  .lvl {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.04em;
    padding: 3px 7px;
    border-radius: 999px;
    border: 1px solid var(--line-3);
    color: var(--text-2);
  }
  .lvl.off {
    opacity: 0.35;
  }
  .lvl.error {
    color: #e5616b;
    border-color: rgba(229, 97, 107, 0.5);
  }
  .lvl.warn {
    color: #ffd27a;
    border-color: rgba(255, 210, 122, 0.5);
  }
  .x {
    width: 28px;
    height: 28px;
    border-radius: 7px;
    color: var(--muted);
  }
  .x:hover {
    background: #1a212a;
    color: var(--text);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 14px;
    border-bottom: 1px solid var(--line);
  }
  .fl {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-3);
  }
  .hint {
    font-size: 10.5px;
    color: var(--text-3);
  }
  .gap {
    flex: 1;
  }
  .follow {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    color: var(--text-2);
  }
  .err {
    padding: 7px 14px;
    font-size: 11.5px;
    color: #e5616b;
    border-bottom: 1px solid var(--line);
  }
  .log {
    flex: 1;
    overflow: auto;
    padding: 8px 0;
    background: #080c11;
  }
  .line {
    padding: 1px 14px;
    font-size: 11.5px;
    line-height: 1.5;
    color: var(--text-2);
    white-space: pre-wrap;
    word-break: break-word;
    border-left: 2px solid transparent;
  }
  .line:hover {
    background: #0d141c;
  }
  .line.error {
    color: #ffb4ad;
    border-left-color: #c8313c;
  }
  .line.warn {
    color: #ffe0ae;
    border-left-color: #b78a34;
  }
  .line.debug,
  .line.trace {
    color: var(--text-3);
  }
  .empty {
    padding: 30px;
    text-align: center;
    color: var(--muted);
    font-size: 12px;
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border-top: 1px solid var(--line-2);
  }
  .path {
    font-size: 10.5px;
    color: var(--text-3);
    max-width: 460px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .warnpill {
    font-size: 10px;
    color: #ffd27a;
    border: 1px solid rgba(255, 210, 122, 0.4);
    border-radius: 999px;
    padding: 1px 7px;
  }
  .ok {
    font-size: 11px;
    color: var(--green);
  }
  .btn {
    border: 1px solid var(--line-3);
    color: var(--text-2);
    font-size: 12px;
    font-weight: 600;
    padding: 6px 11px;
    border-radius: 8px;
  }
  .btn:hover:not(:disabled) {
    border-color: #2a3a4a;
    color: var(--text);
  }
  .btn:disabled {
    opacity: 0.6;
  }
  .btn.cta {
    background: var(--green);
    border-color: var(--green);
    color: #06120c;
  }
</style>
