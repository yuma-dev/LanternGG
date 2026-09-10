import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(async () => ({
  plugins: [sveltekit()],

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // Generated output is not frontend source. Windows can continuously report
      // directory rename events here, making Vite rescan the build tree while idle.
      ignored: ["**/src-tauri/**", "**/build", "**/build/**", "**/.svelte-kit/output/**", "**/.svelte-kit/player-cards-preview/**", "**/artifacts/**"],
    },
  },
}));
