export type Picture = { owner: string; picture: string | null }

// Only a matching account and revision can fill this canvas. A late decode
// must never paint over a sign-out, failed request or newer replacement.
export function pictureView(canvas: HTMLCanvasElement) {
  let revision: string | undefined
  let pending: AbortController | undefined
  return async (user?: Picture) => {
    if (user?.picture && revision === user.picture) return
    pending?.abort()
    revision = undefined
    canvas.hidden = true
    const context = canvas.getContext('2d')!
    context.clearRect(0, 0, 128, 128)
    if (!user?.picture) return
    const request = new AbortController()
    pending = request
    try {
      const response = await fetch('/account/picture', {
        mode: 'same-origin', cache: 'no-store', redirect: 'error', signal: request.signal,
        headers: { 'X-Picture-Owner': user.owner, 'X-Picture-Revision': user.picture },
      })
      if (!response.ok) return
      const image = await createImageBitmap(await response.blob())
      try {
        if (request.signal.aborted) return
        context.drawImage(image, 0, 0)
        revision = user.picture
        canvas.hidden = false
      } finally { image.close() }
    } catch { /* Initials remain visible. */ }
  }
}

export const changes = 'BroadcastChannel' in window ? new BroadcastChannel('ourpanel.identity') : undefined
export function identityChanged() { changes?.postMessage('refresh') }
