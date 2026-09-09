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

  let { children } = $props();
</script>

{@render children()}
