import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { defineConfig } from 'vite'

export default defineConfig({
  root: 'web',
  plugins: [{
    name: 'calendar-notices',
    generateBundle() {
      const notices = [
        'fullcalendar/LICENSE.md', '@fullcalendar/core/LICENSE.md', '@full-ui/headless-calendar/LICENSE.md',
        'preact/LICENSE', 'temporal-polyfill/LICENSE', 'temporal-utils/LICENSE', 'temporal-spec/LICENSE',
      ].map(path => `${path}\n\n${readFileSync(resolve('node_modules', path), 'utf8')}`)
      this.emitFile({ type: 'asset', fileName: 'assets/calendar-licenses.txt', source: notices.join('\n\n') })
    },
  }],
  appType: 'custom',
  server: {
    host: '127.0.0.1',
    strictPort: true,
    fs: { allow: [resolve('web'), resolve('node_modules')] },
    proxy: { '^/(whiteboard|health|calendar/samples|settings(?:/themes)?|themes(?:/.*)?)?(\\?.*)?$': { target: 'http://127.0.0.1:3000', changeOrigin: true } },
  },
  build: {
    outDir: resolve(process.env.OUT_DIR ?? 'target/web', 'shell'),
    emptyOutDir: true,
    assetsInlineLimit: 0,
    rolldownOptions: {
      input: [resolve('web/assets/app.js'), resolve('web/assets/pages.ts'), resolve('web/assets/session.ts'), resolve('web/assets/picture.ts'), resolve('web/assets/shell.css'), resolve('web/assets/setup.ts'), resolve('web/assets/account.ts'), resolve('web/assets/enroll.ts'), resolve('web/assets/security.css')],
      output: {
        entryFileNames: 'assets/[name].js',
        assetFileNames: 'assets/[name][extname]',
      },
    },
  },
})
