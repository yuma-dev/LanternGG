// Seamless in-app updater: checks GitHub Releases (via the Tauri updater plugin), downloads the
// signed NSIS installer, installs it quietly, and relaunches. Shared between the auto-check banner
// and the manual "Check for updates" button in Settings.
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

type Status = "idle" | "checking" | "available" | "downloading" | "installing" | "uptodate" | "error";

class Updater {
  status = $state<Status>("idle");
  message = $state<string | null>(null);
  available = $state<{ version: string; currentVersion: string; notes: string | null } | null>(null);
  downloaded = $state(0);
  total = $state<number | null>(null);
  dismissed = $state(false); // user closed the banner for this available update

  private pending: Update | null = null;

  get busy() {
    return this.status === "checking" || this.status === "downloading" || this.status === "installing";
  }

  /** Check for an update. `silent` suppresses the "checking…"/"up to date" chatter (used on startup). */
  async check(silent = false): Promise<void> {
    if (this.busy) return;
    this.status = "checking";
    if (!silent) this.message = "Checking for updates…";
    try {
      await this.release();
      const update = await check({ timeout: 30_000 });
      if (!update) {
        this.available = null;
        this.status = "uptodate";
        this.message = silent ? null : "You're on the latest version.";
        return;
      }
      this.pending = update;
      this.available = {
        version: update.version,
        currentVersion: update.currentVersion,
        notes: update.body ?? null,
      };
      this.dismissed = false;
      this.status = "available";
      this.message = `Update ${update.version} is available.`;
    } catch (e) {
      // On startup (silent) a missing release/network hiccup shouldn't surface an error toast.
      this.status = silent ? "idle" : "error";
      this.message = silent ? null : String(e);
    }
  }

  /** Download + install the pending update, then relaunch into the new version. */
  async install(): Promise<void> {
    if (!this.pending || this.busy) return;
    this.status = "downloading";
    this.downloaded = 0;
    this.total = null;
    this.message = "Downloading update…";
    try {
      await this.pending.downloadAndInstall((event) => {
        if (event.event === "Started") {
          this.total = event.data.contentLength ?? null;
        } else if (event.event === "Progress") {
          this.downloaded += event.data.chunkLength;
        } else if (event.event === "Finished") {
          this.status = "installing";
          this.message = "Restarting…";
        }
      });
      await relaunch();
    } catch (e) {
      this.status = "error";
      this.message = String(e);
    }
  }

  /** Hide the banner for the current available update (until the next launch / check). */
  dismiss(): void {
    this.dismissed = true;
  }

  private async release(): Promise<void> {
    const pending = this.pending;
    this.pending = null;
    if (pending) {
      try {
        await pending.close();
      } catch {
        // ignore stale updater resource cleanup failures
      }
    }
  }
}

export const updater = new Updater();
