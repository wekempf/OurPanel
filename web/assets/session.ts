// Installed only by session-enabled documents, never by the synthetic preview.
export type Rotation = { csrf: string; document?: string }

export function mutationHeaders(path: string, method: string, base: string, session: Rotation) {
  const url = new URL(path, base)
  if (url.origin !== new URL(base).origin) throw new Error('Expected a same-origin request')
  const headers: Record<string, string> = {}
  if (!['GET', 'HEAD', 'OPTIONS'].includes(method.toUpperCase())) headers['X-CSRF-Token'] = session.csrf
  if (session.document) headers['X-Administration-Document'] = session.document
  return headers
}

// WebKit sends Origin: null for same-origin POSTs under no-referrer. Send
// only our origin, never a page path or query, and never follow redirects.
export const sameSiteRequest = { mode: 'same-origin', redirect: 'error', referrerPolicy: 'strict-origin' } as const

export function notificationDue(previous: number | undefined, now: number) {
  return previous === undefined || now - previous >= 15_000
}

// Concurrent dashboard mounts must not issue competing anonymous cookies.
// Share only the in-flight read: sign-in and sign-out rotate the proof.
let loading: Promise<string> | undefined
export function loadToken() {
  loading ??= readToken().finally(() => { loading = undefined })
  return loading
}

async function readToken() {
  const read = () => fetch('/session/csrf', { mode: 'same-origin', redirect: 'error', cache: 'no-store', signal: AbortSignal.timeout(5000) })
  let response = await read()
  if (response.status === 503) {
    // A brief database admission failure can hide the panel controls at startup.
    await new Promise(resolve => setTimeout(resolve, 100))
    response = await read()
  }
  if (!response.ok) throw new Error('Session unavailable')
  const csrf = await response.text()
  if (!/^[A-Za-z0-9_-]{43}$/.test(csrf)) throw new Error('Invalid session response')
  return csrf
}

export async function browserSession(signal: AbortSignal) {
  let current: Rotation = { csrf: await loadToken() }
  let pending: Promise<void> | undefined
  const previous: Partial<Record<'ordinary' | 'administrative', number>> = {}
  const rotate = (next: Rotation) => { current = next }
  const forgetDocument = () => { current = { csrf: current.csrf } }
  window.addEventListener('pagehide', forgetDocument, { signal })
  signal.addEventListener('abort', forgetDocument, { once: true })

  function refresh() {
    const before = current
    pending ??= loadToken().then(csrf => {
      if (before === current && csrf !== before.csrf) rotate({ csrf })
    }).finally(() => { pending = undefined })
    return pending
  }

  // A rejected mutation belongs to the caller. Refresh the proof, not the request.
  async function request(path: string, init: RequestInit) {
    const headers = new Headers(init.headers)
    const proofs = mutationHeaders(path, init.method ?? 'GET', location.href, current)
    for (const [name, value] of Object.entries(proofs)) headers.set(name, value)
    const requestSignal = init.signal ? AbortSignal.any([signal, init.signal]) : signal
    const response = await fetch(path, { ...init, headers, ...sameSiteRequest, signal: requestSignal })
    if (response.status === 401 || response.status === 403) await refresh()
    return response
  }

  document.addEventListener('htmx:configRequest', event => {
    const { path, verb, headers, formData } = (event as CustomEvent).detail
    try {
      Object.assign(headers, mutationHeaders(path, verb, location.href, current))
      formData.delete('_csrf')
    } catch {
      event.preventDefault()
    }
  }, { signal })
  document.addEventListener('htmx:responseError', event => {
    const status = (event as CustomEvent).detail.xhr.status
    if (status === 401 || status === 403) void refresh().catch(forgetDocument)
  }, { signal })

  // Native POST forms opt in explicitly. Document-bound administration uses
  // scripted requests so its proof is never written to markup or URLs.
  document.addEventListener('formdata', event => {
    const form = event.target
    if (!(form instanceof HTMLFormElement) || !form.hasAttribute('data-session')) return
    // A submitter override can put a POST field in a URL or change the destination.
    if (Array.from(form.elements).some(field => field.matches('[formaction],[formmethod]'))) return
    if (form.method === 'post' && new URL(form.action).origin === location.origin) {
      event.formData.set('_csrf', current.csrf)
    }
  }, { signal })

  async function interaction(kind: 'ordinary' | 'administrative') {
    const now = performance.now()
    if (!notificationDue(previous[kind], now)) return
    previous[kind] = now
    const path = kind === 'administrative' ? '/session/administrative-activity' : '/session/activity'
    return request(path, { method: 'POST' })
  }
  return { request, interaction, rotate, refresh, forgetDocument }
}
