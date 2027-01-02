// Keep the originating view mounted: calendar filters, scroll positions and
// unfinished forms belong to this document, never to the URL or history.
type Visit = { page: HTMLElement; opener: HTMLElement | null; title: string; key: number }
const visits: Visit[] = []
const suspended = new Set<HTMLElement>()
let sequence = 0
let leaving = false

// A confirmation has no history entry and never stores private text outside
// the live document. Only activating the named action resolves it positively.
let confirmation: { owner: HTMLElement; dialog: HTMLDialogElement } | undefined

export function cancelConfirmation(root: HTMLElement) {
  if (confirmation && root.contains(confirmation.owner)) {
    // Access may change after close() but before the queued close event.
    confirmation.dialog.returnValue = ''
    confirmation.dialog.close()
  }
}

export function confirmLoss(owner: HTMLElement, action: string, effect: string, item: string | HTMLImageElement = ''): Promise<boolean> {
  if (confirmation || leaving || !owner.isConnected) return Promise.resolve(false)
  const template = document.querySelector<HTMLTemplateElement>('#confirmation')!
  const dialog = template.content.querySelector('dialog')!.cloneNode(true) as HTMLDialogElement
  const accept = dialog.querySelector<HTMLButtonElement>('[data-destructive]')!
  accept.textContent = action
  dialog.querySelector('#confirmation-title')!.textContent = `${action}?`
  dialog.querySelector('#confirmation-item')!.append(typeof item === 'string' ? item : item.cloneNode())
  dialog.querySelector('#confirmation-effect')!.textContent = effect
  const opener = document.activeElement
  document.body.append(dialog)
  confirmation = { owner, dialog }
  return new Promise(resolve => {
    accept.onclick = () => dialog.close('accept')
    dialog.querySelector<HTMLButtonElement>('[autofocus]')!.onclick = () => dialog.close()
    dialog.onclick = event => {
      if (event.target !== dialog) return
      const { left, top, right, bottom } = dialog.getBoundingClientRect()
      if (event.clientX < left || event.clientX > right || event.clientY < top || event.clientY > bottom) dialog.close()
    }
    dialog.onclose = () => {
      const accepted = dialog.returnValue === 'accept' && owner.isConnected && !leaving && !owner.closest('[hidden], [inert]')
      confirmation = undefined
      dialog.remove()
      if (document.activeElement === document.body && opener instanceof HTMLElement) opener.focus({ preventScroll: true })
      resolve(accepted)
    }
    dialog.showModal()
  })
}

export function guardDraft(page: HTMLElement, busy: () => boolean, dirty: () => boolean, action: string, discard = () => finishPage(page)) {
  page.addEventListener('pageback', event => {
    if (busy()) { event.preventDefault(); return }
    if (!dirty()) return
    event.preventDefault()
    void confirmLoss(page, action, 'Unsaved changes will be lost. Changes already saved will stay in place.').then(accepted => {
      if (accepted && !busy()) discard()
    })
  })
}

function activate(page?: HTMLElement) {
  for (const node of suspended) node.inert = false
  suspended.clear()
  // Do not undo other locks (a pending save, revoked access, etc.).
  for (let child = page; child && child !== document.body; child = child.parentElement ?? undefined) {
    for (const sibling of child.parentElement!.children) {
      if (sibling !== child && sibling instanceof HTMLElement && !sibling.inert) {
        sibling.inert = true
        suspended.add(sibling)
      }
    }
  }
}

function focusPage(page: HTMLElement) {
  const target = page.querySelector<HTMLElement>('[data-initial-focus]') ?? page
  target.focus({ preventScroll: true })
}

export function openPage(page: HTMLElement, opener = document.activeElement) {
  if (leaving || !page.hidden) return
  const key = ++sequence
  history.pushState({ ourpanelPage: key }, '')
  visits.push({ page, opener: opener instanceof HTMLElement ? opener : null, title: document.title, key })
  page.hidden = false
  activate(page)
  page.scrollTop = 0
  document.title = `${page.dataset.subpage} · OurPanel`
  focusPage(page)
}

function unwind(index: number) {
  const target = visits[index]!
  const removed = visits.splice(index)
  for (const { page } of removed) {
    cancelConfirmation(page)
    page.hidden = true
  }
  activate(visits.at(-1)?.page)
  document.title = target.title
  target.opener?.focus({ preventScroll: true })
  if (document.activeElement === document.body) {
    const parent = visits.at(-1)?.page ?? document.querySelector<HTMLElement>('#page')
    parent?.focus({ preventScroll: true })
  }
  for (const { page } of removed.reverse()) page.dispatchEvent(new Event('pageleave'))
}

// A completed action or revoked access can retire an entire nested flow.
// Clear it immediately, even when the browser defers history traversal.
export function finishPage(page: HTMLElement | null) {
  const index = visits.findIndex(visit => visit.page === page)
  if (index < 0) return
  const count = visits.length - index
  unwind(index)
  if (!leaving) history.go(-count)
}

export function closePages(root: HTMLElement) {
  const first = visits.find(visit => root.contains(visit.page))
  if (first) finishPage(first.page)
}

function canLeave(page: HTMLElement) {
  return page.dispatchEvent(new Event('pageback', { cancelable: true }))
}
function back() {
  const visit = visits.at(-1)
  if (visit && canLeave(visit.page)) finishPage(visit.page)
}

document.addEventListener('click', event => {
  if (event.target instanceof Element && event.target.closest('[data-page-back]')) back()
})
window.addEventListener('keydown', event => {
  if (event.key !== 'Escape' || event.isComposing) return
  if (confirmation) {
    event.stopImmediatePropagation()
    return // Native dialog cancellation, not Back from the underlying editor.
  }
  if (!visits.length) return
  event.preventDefault()
  event.stopImmediatePropagation()
  if (!event.repeat) back()
}, true)
window.addEventListener('popstate', event => {
  const key = event.state?.ourpanelPage
  if (!visits.length && !key) return
  // A same-document Back must not trigger an HTMX history fetch.
  event.stopImmediatePropagation()
  const index = visits.findIndex(visit => visit.key === key) + 1
  if (key && !index) return // Never recreate a closed private view on Forward.
  if (index === visits.length) return
  if (confirmation) {
    confirmation.dialog.close()
    history.go(visits.length - index)
    return
  }
  for (const { page } of visits.slice(index).reverse()) {
    if (!canLeave(page)) {
      history.go(visits.length - index)
      return
    }
  }
  unwind(index)
}, true)
window.addEventListener('pagehide', () => {
  leaving = true
  cancelConfirmation(document.body)
  if (visits.length) unwind(0)
})
window.addEventListener('pageshow', () => { leaving = false })
