import { loadToken, sameSiteRequest } from './session.ts'
import { changes } from './picture.ts'
import { cancelConfirmation, confirmLoss } from './pages.ts'

type Photo = { id: string; revision: string; deleted: boolean }
type Collection = { manage: boolean; photos: Photo[] }
const local = { cache: 'no-store', mode: 'same-origin', redirect: 'error' } as const

// Never put private identifiers in request URLs or persist photo bytes locally.
export async function photograph(id: string, preview = false) {
  const headers: Record<string,string> = { 'X-Photo-Id': id }
  if (preview) headers['X-Preview'] = '1'
  const response = await fetch('/album/photo', { ...local, headers, signal: AbortSignal.timeout(10000) })
  if (!response.ok) throw new Error()
  const data = await response.blob()
  return new Promise<string>((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result))
    reader.onerror = () => reject(new Error())
    reader.readAsDataURL(data)
  })
}

async function resize(file: File) {
  if (!file.type.startsWith('image/') || file.type === 'image/svg+xml' || file.size > 24 * 1024 * 1024) throw new Error()
  const image = await createImageBitmap(file, { imageOrientation: 'from-image' })
  const canvas = document.createElement('canvas')
  try {
    if (image.width * image.height > 50_000_000) throw new Error()
    const scale = Math.min(1, 1920 / Math.max(image.width, image.height))
    canvas.width = Math.max(1, Math.round(image.width * scale))
    canvas.height = Math.max(1, Math.round(image.height * scale))
    const ctx = canvas.getContext('2d')!
    ctx.fillStyle = 'white'
    ctx.fillRect(0, 0, canvas.width, canvas.height)
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height)
    for (const quality of [.86, .7, .5]) {
      const jpeg = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, 'image/jpeg', quality))
      if (jpeg && jpeg.size <= 1024 * 1024) return jpeg
    }
    throw new Error()
  } finally {
    image.close()
    canvas.width = canvas.height = 0
  }
}

async function post(path: string, body: Blob | string) {
  const headers = { 'X-CSRF-Token': await loadToken(), 'Content-Type': typeof body === 'string' ? 'application/json' : 'image/jpeg' }
  return fetch(path, { ...local, ...sameSiteRequest, headers, method: 'POST', body, signal: AbortSignal.timeout(30000) })
}

export function mountAlbum(editor: HTMLElement, update: (ids: string[]) => void) {
  const section = editor.querySelector<HTMLElement>('[data-album]')!
  const grid = editor.querySelector<HTMLElement>('[data-shared]')!
  const input = editor.querySelector<HTMLInputElement>('[data-files]')!
  const add = editor.querySelector<HTMLButtonElement>('[data-upload]')!
  const message = editor.querySelector<HTMLElement>('[data-transfer]')!
  const info = editor.querySelector<HTMLElement>('[data-album-info]')!
  let collection: Collection = { manage: false, photos: [] }
  let trash = false
  let loading = 0
  let rendering = 0
  let identity = 0
  let busy = false

  async function change(photo: Photo, action: 'delete' | 'restore' | 'purge', preview: HTMLImageElement) {
    if (busy || !collection.manage) return
    if (action === 'purge' && !await confirmLoss(preview, 'Delete photo permanently', 'Nobody in the household will be able to restore this photo from Deleted.', preview)) return
    busy = add.disabled = true
    try {
      const response = await post('/album/change', JSON.stringify({ id: photo.id, revision: photo.revision, action }))
      message.textContent = response.ok ? (action === 'delete' ? 'Removed. Open Deleted to restore it.' : 'Collection updated.') : 'Could not change this photo. Check the collection again.'
    } catch { message.textContent = 'Could not confirm the change. Check before retrying.' }
    finally { busy = add.disabled = false; await refresh() }
  }
  async function render() {
    const ticket = ++rendering
    grid.replaceChildren()
    section.hidden = !collection.manage
    if (editor.hidden || section.hidden) return
    add.hidden = trash
    for (const photo of collection.photos.filter(photo => photo.deleted === trash)) {
      const card = document.createElement('div')
      const image = new Image()
      image.alt = 'Household photo'
      card.append(image)
      const action = (name: string, kind: 'delete' | 'restore' | 'purge') => {
        const button = document.createElement('button')
        button.textContent = name
        button.disabled = kind === 'purge'
        if (kind === 'purge') image.onload = () => { button.disabled = false }
        button.onclick = () => void change(photo, kind, image)
        card.append(button)
      }
      if (trash) { action('Restore', 'restore'); action('Delete permanently', 'purge') }
      else action('Delete', 'delete')
      grid.append(card)
      // Fetch serially to leave the other database reader available for the dashboard.
      try { image.src = await photograph(photo.id, true) }
      catch { image.alt = 'Preview unavailable'; card.querySelectorAll('button').forEach(button => button.disabled = true) }
      if (ticket !== rendering) return
    }
  }
  function apply(next: Collection) {
    if (JSON.stringify(next) === JSON.stringify(collection)) return
    cancelConfirmation(editor)
    collection = next
    update(next.photos.filter(p => !p.deleted).map(p => p.id))
    void render()
  }
  function clear() {
    identity++
    loading++
    apply({ manage: false, photos: [] })
    message.textContent = ''
    input.value = ''
  }
  async function refresh() {
    const ticket = ++loading
    if (document.hidden) return
    try {
      await loadToken()
      const response = await fetch('/album', { ...local, signal: AbortSignal.timeout(10000) })
      if (ticket !== loading) return
      if (response.status === 401 || response.status === 403) {
        clear()
        info.textContent = 'Sign in to add and manage household photos.'
        return
      }
      if (!response.ok) throw new Error()
      const next: Collection = await response.json()
      if (ticket !== loading) return
      info.textContent = next.manage ? '' : 'Sign in on your phone to manage household photos.'
      apply(next)
    } catch {
      if (ticket !== loading) return
      apply({ manage: false, photos: [] })
      info.textContent = 'Household photos unavailable. Reopen to try again.'
    }
  }
  add.onclick = () => input.click()
  input.onchange = async () => {
    const files = Array.from(input.files ?? [])
    input.value = ''
    if (busy || !collection.manage || !files.length) return
    const owner = identity
    busy = add.disabled = true
    let uploaded = 0, skipped = 0, problem = ''
    try {
      for (const [index, file] of files.entries()) {
        message.textContent = `Adding ${index + 1} of ${files.length}…`
        const jpeg = await resize(file).catch(() => null)
        if (identity !== owner || !collection.manage) return
        if (!jpeg) { skipped++; continue }
        const response = await post('/album/upload', jpeg)
        if (response.status === 507) { problem = 'Collection full. Permanently delete photos from Deleted to free space.'; break }
        if (!response.ok) throw new Error()
        uploaded++
      }
    } catch { problem = 'Upload interrupted. Check the collection before retrying.' }
    finally {
      busy = add.disabled = false
      if (identity === owner) {
        message.textContent = `Added ${uploaded} of ${files.length}. ${skipped ? 'Some images could not be resized. Try JPEG or PNG up to 24 MiB. ' : ''}${problem}`
        await refresh()
      }
    }
  }
  changes?.addEventListener('message', () => { clear(); void refresh() })
  window.addEventListener('pagehide', clear)
  document.addEventListener('visibilitychange', () => { if (document.hidden) clear(); else void refresh() })
  editor.addEventListener('pageback', event => { if (busy) event.preventDefault() })
  editor.addEventListener('pageleave', () => { rendering++; grid.replaceChildren() })
  window.setInterval(() => { if (!busy && !document.hidden) void refresh() }, 30_000)
  void refresh()
  return {
    show(deleted: boolean) { trash = deleted; void render(); void refresh() },
    deleted: () => collection.photos.filter(p => p.deleted).length,
  }
}
