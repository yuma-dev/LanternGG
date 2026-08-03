<script lang="ts">
  import "../app.css";
  import { installGlobalCapture } from "$lib/log";

  // Both windows mount through this layout, so it is the one place that covers them at once.
  // Installs window.onerror, unhandledrejection, and console.* capture, so a JS exception in
  // either webview lands in the same log file as everything else. Runs at module scope rather
  // than in onMount: an error thrown during a component's own initialization is exactly the
  // kind we were missing.
  installGlobalCapture();

  let { children } = $props();
</script>

{@render children()}
