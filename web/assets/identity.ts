import { browserSession } from './session.ts'

import { changes, pictureView, type Picture } from './picture.ts'

type Identity = Picture & { initials: string; administrator: boolean; elevated: boolean }

export function mountIdentity() {
  const link = document.querySelector<HTMLAnchorElement>('.account-link')!
  const settings = document.querySelector<HTMLElement>('[data-household]')
  const picture = pictureView(link.querySelector<HTMLCanvasElement>('[data-picture]')!)
  const lifetime = new AbortController()
  const { signal } = lifetime
  let session: Awaited<ReturnType<typeof browserSession>> | undefined
  let pending = false
  let timer = 0
  function show(user?: Identity) {
    document.body.toggleAttribute('data-signed-in', !!user)
    if (!user) document.querySelector<HTMLDialogElement>('[data-appointment][open][data-member]')?.close()
    void picture(user)
    link.title = user ? 'My Account' : 'Sign in'
    link.setAttribute('aria-label', user?.elevated ? 'My Account · Administrator access active' : link.title)
    link.querySelector<HTMLElement>('[data-person]')!.hidden = !!user?.initials
    link.querySelector<HTMLElement>('[data-initials]')!.textContent = user?.initials ?? ''
    link.querySelector<HTMLElement>('[data-elevated]')!.hidden = !user?.elevated
    if (settings) settings.hidden = !user?.administrator
    document.querySelector<HTMLElement>('[data-administration]')!.hidden = !user?.administrator
  }
  const remote = document.body.hasAttribute('data-remote')
  function hideRemote() {
    document.querySelectorAll('dialog[open]').forEach(dialog => (dialog as HTMLDialogElement).close())
    document.body.hidden = true
    location.replace('/account')
  }
  async function refresh() {
    if (pending || document.hidden || signal.aborted) return
    pending = true
    clearTimeout(timer)
    try {
      session ??= await browserSession(signal)
      const response = await session.request('/account/identity', { method: 'GET' })
      const identity: Identity | null = response.ok ? await response.json() : null
      if (signal.aborted) return
      if (remote && (response.status === 401 || response.status === 403 || response.ok && !identity)) return hideRemote()
      show(identity ?? undefined)
      if (identity || remote) timer = window.setTimeout(refresh, identity?.elevated ? 15000 : 60000)
    } catch {
      show()
      if (remote && !signal.aborted) timer = window.setTimeout(refresh, 15000)
    } finally { pending = false }
  }
  for (const name of ['pointerdown', 'keydown']) document.addEventListener(name, () => {
    if (!session) return void refresh()
    void session.interaction('ordinary').then(response => {
      if (response && !response.ok) void refresh()
    }).catch(() => show())
  }, { signal })
  changes?.addEventListener('message', () => {
    if (remote) return hideRemote()
    show(); void refresh()
  })
  window.addEventListener('focus', refresh, { signal })
  document.addEventListener('visibilitychange', refresh, { signal })
  window.addEventListener('pagehide', () => {
    clearTimeout(timer)
    changes?.close()
    lifetime.abort()
    show()
  }, { once: true })
  window.addEventListener('pageshow', event => { if (event.persisted) location.reload() })
  void refresh()
}
