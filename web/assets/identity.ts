import { browserSession } from './session.ts'

type Identity = { initials: string; administrator: boolean; elevated: boolean }

export function mountIdentity() {
  const link = document.querySelector<HTMLAnchorElement>('.account-link')!
  const settings = document.querySelector<HTMLElement>('[data-household]')
  const lifetime = new AbortController()
  const { signal } = lifetime
  let session: Awaited<ReturnType<typeof browserSession>> | undefined
  let pending = false
  let timer = 0
  function show(user?: Identity) {
    link.title = user ? 'My Account' : 'Sign in'
    link.setAttribute('aria-label', user?.elevated ? 'My Account · Administrator access active' : link.title)
    link.querySelector<HTMLElement>('[data-person]')!.hidden = !!user?.initials
    link.querySelector<HTMLElement>('[data-initials]')!.textContent = user?.initials ?? ''
    link.querySelector<HTMLElement>('[data-elevated]')!.hidden = !user?.elevated
    if (settings) settings.hidden = !user?.administrator
    document.querySelector<HTMLElement>('[data-administration]')!.hidden = !user?.administrator
  }
  async function refresh() {
    if (pending || document.hidden || signal.aborted) return
    pending = true
    clearTimeout(timer)
    try {
      session ??= await browserSession(signal)
      const response = await session.request('/account/identity', { method: 'GET' })
      const identity: Identity | null = response.ok ? await response.json() : null
      show(identity ?? undefined)
      if (identity?.elevated) timer = window.setTimeout(refresh, 15000)
    } catch { show() } finally { pending = false }
  }
  for (const name of ['pointerdown', 'keydown']) document.addEventListener(name, () => {
    if (!session) return void refresh()
    void session.interaction('ordinary').then(response => {
      if (response && !response.ok) void refresh()
    }).catch(() => show())
  }, { signal })
  window.addEventListener('focus', refresh, { signal })
  document.addEventListener('visibilitychange', refresh, { signal })
  window.addEventListener('pagehide', () => {
    clearTimeout(timer)
    lifetime.abort()
    show()
  }, { once: true })
  window.addEventListener('pageshow', event => { if (event.persisted) location.reload() })
  void refresh()
}
