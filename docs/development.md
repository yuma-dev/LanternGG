# Development runtime and performance

The Tauri debug app uses the Vite server on port 1420. Its Node process is development tooling, separate from the native executable and its WebView2 processes.

Both `vite.config.js` and the standalone card preview exclude generated `build` output (the directory itself and descendants), SvelteKit output, the card-preview cache, screenshots under `artifacts`, and native sources/build output from frontend watching. Keep source watching enabled; do not slow roster polling to compensate for dev-tool CPU use.

## 0.14.5 investigation, 2026-09-10

A three-second process CPU sample found the Vite Node process using 13.8% of total system CPU, the native app approximately 0.9%, and its active WebView2 processes approximately 2 to 3%. Node CPU profiling showed filesystem watching, path normalization, lstat and directory reads. A short debugger capture found hundreds of repeated rename notifications for the generated `build` directory, including Windows extended-length path names.

Excluding generated output caused Vite to reload its configuration. A subsequent five-second idle sample measured its CPU at 0.00% rounded to two decimals. The underlying source of the Windows rename notifications was not established; ignoring generated output removes the unnecessary watcher work regardless. The temporary Node inspector was closed after profiling. These are point-in-time measurements, not guarantees for compilation or active gameplay.

Validation: confirm hot reload still watches frontend sources and use `npm run check` and `npm run build` after configuration changes.
