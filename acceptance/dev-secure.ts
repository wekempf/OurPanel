import { execFileSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { serveSecure } from './secure.ts'

async function listen(port: number) {
  const directory = mkdtempSync(join(tmpdir(), 'ourpanel-dev-'))
  try {
    // No -install: trusting the developer CA is a separate, explicit decision.
    execFileSync('mkcert', [
      '-cert-file', join(directory, 'server.pem'), '-key-file', join(directory, 'server.key'),
      'lan.localhost', 'remote.localhost', 'proxy.localhost',
    ])
    return await serveSecure(directory, port, 'localhost')
  } finally {
    rmSync(directory, { recursive: true, force: true })
  }
}

const fixture = spawn('cargo', ['run', '--locked', '--offline', '--quiet', '--example', 'fixture'], {
  stdio: ['ignore', 'pipe', 'inherit'],
})
const exit = once(fixture, 'exit')
const stop = () => fixture.kill('SIGTERM')
process.once('SIGINT', stop)
process.once('SIGTERM', stop)
let secure: Awaited<ReturnType<typeof serveSecure>> | undefined
try {
  const lines = createInterface({ input: fixture.stdout })
  for await (const line of lines) {
    const port = /^OurPanel fixture: http:\/\/127\.0\.0\.1:(\d+)$/.exec(line)?.[1]
    if (!port) continue
    secure = await listen(Number(port))
    console.log('Synthetic dashboard only. All three endpoints are anonymous. Stop with Ctrl+C.')
    for (const [lane, url] of Object.entries(secure.urls)) console.log(`${lane}: ${url}`)
    break
  }
  if (!secure) throw new Error('The loopback fixture did not start')
  const [code] = await exit
  if (code) process.exitCode = code
} finally {
  stop()
  secure?.close()
}
