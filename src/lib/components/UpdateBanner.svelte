<script lang="ts">
  import { updater } from "../updater.svelte";

  const pct = $derived(
    updater.total ? Math.min(100, Math.round((updater.downloaded / updater.total) * 100)) : null,
  );
  const mb = (n: number) => (n / 1024 / 1024).toFixed(1);

  // Show while an update is available (and not dismissed) or while it's downloading/installing.
  const show = $derived(
    (updater.status === "available" && !updater.dismissed) ||
      updater.status === "downloading" ||
      updater.status === "installing",
  );
</script>

{#if show}
  <div class="banner" class:busy={updater.busy}>
    {#if updater.status === "available"}
      <div class="info">
        <div class="title">Update {updater.available?.version} available</div>
        <div class="sub">You're on {updater.available?.currentVersion}</div>
      </div>
      <button class="ghost" onclick={() => updater.dismiss()}>Later</button>
      <button class="cta" onclick={() => updater.install()}>Update now</button>
    {:else}
      <div class="info">
        <div class="title">{updater.message ?? "Updating…"}</div>
        {#if updater.status === "downloading" && pct !== null}
          <div class="bar"><span style="width:{pct}%"></span></div>
          <div class="sub">{mb(updater.downloaded)}{updater.total ? ` / ${mb(updater.total)}` : ""} MB</div>
        {:else}
          <div class="sub">Please wait…</div>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .banner {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 90;
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 280px;
    max-width: 360px;
    padding: 12px 14px;
    background: linear-gradient(180deg, rgba(31, 209, 135, 0.06), transparent 60%), #0f1620;
    border: 1px solid var(--green);
    border-radius: 12px;
    box-shadow:
      0 18px 50px rgba(0, 0, 0, 0.5),
      0 0 30px -12px var(--green-glow);
    animation: rise 0.16s ease;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  .banner.busy {
    border-color: var(--line-3);
  }
  .info {
    flex: 1;
    min-width: 0;
  }
  .title {
    font-size: 13px;
    font-weight: 700;
    color: var(--text);
  }
  .sub {
    font-size: 11px;
    color: var(--muted);
    margin-top: 2px;
  }
  .bar {
    height: 5px;
    border-radius: 3px;
    background: #1d2530;
    margin: 6px 0 4px;
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--green);
    transition: width 0.15s;
  }
  .cta {
    flex: none;
    background: linear-gradient(180deg, #2adf93, var(--green-2));
    color: var(--green-ink);
    font-weight: 700;
    font-size: 12.5px;
    padding: 8px 13px;
    border-radius: 8px;
  }
  .ghost {
    flex: none;
    color: var(--muted);
    font-size: 12.5px;
    padding: 8px 8px;
    border-radius: 8px;
  }
  .ghost:hover {
    color: var(--text);
  }
</style>
