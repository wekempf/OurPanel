import { resolve } from 'node:path'
import { defineConfig } from 'vite'

export default defineConfig({
  root: 'web',
  appType: 'custom',
  server: {
    host: '127.0.0.1',
    strictPort: true,
    fs: { allow: [resolve('web'), resolve('node_modules')] },
    proxy: { '^/(whiteboard|health)?(\\?.*)?$': 'http://127.0.0.1:3000' },
  },
  build: {
    outDir: resolve(process.env.OUT_DIR ?? 'target/web', 'shell'),
    emptyOutDir: true,
    assetsInlineLimit: 0,
    rolldownOptions: {
      input: [resolve('web/assets/app.js'), resolve('web/assets/shell.css')],
      output: {
        entryFileNames: 'assets/[name].js',
        assetFileNames: 'assets/[name][extname]',
      },
    },
  },
})
