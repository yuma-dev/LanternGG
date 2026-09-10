import { createServer } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';
const root = fileURLToPath(new URL('../../',import.meta.url));
const server = await createServer({root,publicDir:'static',configFile:false,cacheDir:'.svelte-kit/player-cards-preview',plugins:[svelte({configFile:false})],
  resolve:{alias:{$lib:fileURLToPath(new URL('../../src/lib',import.meta.url)),
    '@tauri-apps/api/window':fileURLToPath(new URL('./window-stub.ts',import.meta.url))}},
  server:{host:'127.0.0.1',port:1421,strictPort:true,watch:{ignored:['**/src-tauri/**','**/build','**/build/**','**/.svelte-kit/output/**','**/.svelte-kit/player-cards-preview/**','**/artifacts/**']}}});
await server.listen();
console.log('Player cards fixture: http://127.0.0.1:1421/tests/player-cards/preview.html');
