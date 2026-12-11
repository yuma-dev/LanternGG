<script lang="ts">
  import "../app.css";
  import { installGlobalCapture } from "$lib/log";

  // Both windows mount through this layout, so it is the one place that covers them at once.
  // Installs window.onerror, unhandledrejection, and console.* capture, so a JS exception in
  // either webview lands in the same log file as everything else. Runs at module scope rather
  // than in onMount: an error thrown during a component's own initialization is exactly the
  // kind we were missing.
  installGlobalCapture();

  // Kill the WebView2 default context menu in both windows. On the overlay a right-click was
  // opening "Print" / "Save as" over the game; in the app it is a browser menu that belongs to
  // no part of the UI. The overlay additionally passes right-clicks through to the game (see
  // the mouse hook in src-tauri/src/hotkeys.rs) - this is the second half of that, for the
  // frames where the click still reaches the webview.
  if (typeof document !== "undefined") {
    document.addEventListener("contextmenu", (e) => e.preventDefault());
  }

  // Pause every CSS animation while the app window isn't focused (html.unfocused, see app.css).
  // PERF: lib.rs disables Chromium's occlusion detection + backgrounding so the overlay keeps
  // painting over a borderless game - which also means a hidden/minimized MAIN window is never
  // throttled. One infinite animation (the 7px "In Game" status dot) then made Chromium
  // composite at the display rate (166 fps measured) for the whole match: ~27% of a core in the
  // WebView2 GPU process + ~6% renderer, back to ~0% the moment it was paused (CDP A/B).
  // The overlay is excluded: it is never focused (WS_EX_NOACTIVATE) and has no looping animations.
  if (typeof window !== "undefined" && !location.pathname.startsWith("/overlay")) {
    const sync = () => document.documentElement.classList.toggle("unfocused", !document.hasFocus());
    window.addEventListener("focus", sync);
    window.addEventListener("blur", sync);
    sync();
  }

  let { children } = $props();
</script>

{@render children()}
