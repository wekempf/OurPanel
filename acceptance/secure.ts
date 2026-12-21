// Test-only HTTPS front ends to the synthetic Rust fixture, not access controls.
import { once } from 'node:events'
import { readFileSync } from 'node:fs'
import { request, type OutgoingHttpHeaders } from 'node:http'
import { createServer, type Server } from 'node:https'
import { join } from 'node:path'

const loopback = '127.0.0.1'
const lanes = ['lan', 'remote', 'proxy'] as const
export type Lane = typeof lanes[number]

export async function serveSecure(directory: string, port: number, domain: 'panel.test' | 'localhost') {
  const tls = {
    key: readFileSync(join(directory, 'server.key')),
    cert: readFileSync(join(directory, 'server.pem')),
    handshakeTimeout: 5000,
  }
  const servers: Server[] = []
  const urls = {} as Record<Lane, string>
  function close() {
    for (const server of servers) {
      server.close()
      server.closeAllConnections()
    }
  }

  try {
    for (const lane of lanes) {
      const server = createServer(tls, (client, response) => {
        const host = new URL(urls[lane]).host
        if (client.headers.host !== host || !client.url?.startsWith('/')) {
          response.writeHead(421).end()
          return
        }
        // The destination is fixed. Construct forwarding evidence ourselves on the proxy path only.
        const headers: OutgoingHttpHeaders = { ...client.headers, host }
        for (const key of Object.keys(headers)) {
          if (key === 'forwarded' || key.startsWith('x-forwarded-')) delete headers[key]
        }
        if (lane === 'proxy') {
          headers['x-forwarded-host'] = host
          headers['x-forwarded-proto'] = 'https'
        }
        const upstream = request({ host: loopback, port, method: client.method, path: client.url, headers }, (result) => {
          response.writeHead(result.statusCode ?? 502, result.headers)
          result.on('error', () => response.destroy())
          result.pipe(response)
        })
        upstream.on('error', () => {
          if (response.headersSent) response.destroy()
          else response.writeHead(502).end()
        })
        response.on('close', () => upstream.destroy())
        client.pipe(upstream)
      })
      servers.push(server)
      server.listen(0, loopback)
      await once(server, 'listening')
      const address = server.address()
      if (!address || typeof address === 'string') throw new Error('Missing fixture address')
      urls[lane] = `https://${lane}.${domain}:${address.port}`
    }
    return { urls, close }
  } catch (error) {
    close()
    throw error
  }
}
