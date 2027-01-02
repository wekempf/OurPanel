import { openPage } from './pages.ts'
import { mountAlbum, photograph } from './album.ts'
import { PhotoOrder } from './photo-order.ts'

const key = 'ourpanel.display.sleep'

export function mountSleep() {
  const moon = document.querySelector<HTMLButtonElement>('[data-sleep]')
  if (!moon) return
  const display = document.querySelector<HTMLDialogElement>('#sleep-display')!
  const slide = display.querySelector<HTMLElement>('[data-slide]')!
  const editor = document.querySelector<HTMLElement>('#sleep-photos')!
  const delay = editor.querySelector<HTMLSelectElement>('[data-idle]')!
  const removed = editor.querySelector<HTMLButtonElement>('[data-removed]')!
  const status = editor.querySelector<HTMLElement>('[data-stock-count]')!
  const warning = editor.querySelector<HTMLElement>('[role=alert]')!
  const cards = [...editor.querySelectorAll<HTMLElement>('[data-photo]')]
  const deleted = new Set<string>()
  let trash = false
  let shared: string[] = []
  const album = mountAlbum(editor, ids => {
    const changed = JSON.stringify(shared) !== JSON.stringify(ids)
    shared = ids
    if (!editor.hidden) render()
    if (changed && display.open) play()
  })

  function restore() {
    deleted.clear()
    delay.value = editor.dataset.panel === 'true' ? '5' : '0'
    try {
      const saved = JSON.parse(localStorage.getItem(key) ?? 'null')
      if ([...delay.options].some(option => option.value === saved?.minutes)) delay.value = saved.minutes
      if (Array.isArray(saved?.deleted)) {
        for (const card of cards) {
          if (saved.deleted.includes(card.dataset.photo)) deleted.add(card.dataset.photo!)
        }
      }
    } catch { warning.hidden = false }
  }
  function save() {
    try {
      localStorage.setItem(key, JSON.stringify({ minutes: delay.value, deleted: [...deleted] }))
      warning.hidden = true
    } catch { warning.hidden = false }
  }
  // Each remote image needs a session check. Avoid competing for both
  // database readers with a burst of stock requests when the editor opens.
  let previewRun = 0
  async function loadPreviews(run: number) {
    for (const card of cards) {
      if (run !== previewRun || editor.hidden) return
      if (card.hidden) continue
      const preview = card.querySelector('img')!
      if (preview.naturalWidth) continue
      if (!preview.src || preview.complete) preview.src = preview.dataset.src!
      try { await preview.decode() }
      catch { preview.alt = 'Preview unavailable' }
    }
  }
  function render() {
    removed.textContent = trash ? 'Back to photos' : `Deleted (${deleted.size + album.deleted()})`
    const count = trash ? deleted.size : cards.length - deleted.size
    status.textContent = count ? `${count} stock photo${count === 1 ? '' : 's'}` : trash
      ? 'No deleted stock photos.' : shared.length ? 'No stock photos selected.' : 'No photos. Sleep will show a dark screen.'
    for (const card of cards) {
      card.hidden = deleted.has(card.dataset.photo!) !== trash
      if (card.hidden) continue
      const button = card.querySelector('button')!
      button.textContent = trash ? 'Restore' : 'Delete'
      button.setAttribute('aria-label', `${button.textContent} ${card.querySelector('strong')!.textContent}`)
    }
    void loadPreviews(++previewRun)
  }
  for (const [index, card] of cards.entries()) {
    card.querySelector('button')!.onclick = () => {
      const id = card.dataset.photo!
      if (trash) deleted.delete(id)
      else deleted.add(id)
      save()
      render()
      const next = cards.slice(index + 1).find(item => !item.hidden) ?? cards.slice(0, index).reverse().find(item => !item.hidden)
      const focus = next?.querySelector('button') ?? removed
      focus.focus()
    }
  }
  removed.onclick = () => {
    trash = !trash
    render()
    album.show(trash)
    editor.querySelector('.photo-scroll')!.scrollTop = 0
  }
  delay.onchange = save
  function manage() {
    trash = false
    openPage(editor, document.activeElement?.matches('[data-manage-photos]') ? document.activeElement : moon)
    render()
    album.show(false)
    editor.querySelector('.photo-scroll')!.scrollTop = 0
  }
  document.querySelector('[data-manage-photos]')?.addEventListener('click', manage)

  const hint = display.querySelector<HTMLElement>('.wake-hint')!
  const wake = display.querySelector('button')!
  let advance: number | undefined
  let hideHint: number | undefined
  let generation = 0
  let order: PhotoOrder<HTMLElement | string> | undefined
  let swipe: PointerEvent | undefined

  async function show(direction: -1 | 0 | 1) {
    const run = ++generation
    clearTimeout(advance)
    if (document.hidden || !display.open) return
    const card = order?.move(direction)
    if (!card) return
    const image = new Image()
    image.alt = typeof card === 'string' ? 'Household photo' : card.querySelector('strong')!.textContent ?? ''
    image.draggable = false
    try {
      image.src = typeof card === 'string' ? await photograph(card) : `/photos/${card.dataset.photo}.webp`
      await image.decode()
      if (run !== generation || !display.open) return
      slide.replaceChildren(image)
      if (cards.length - deleted.size + shared.length === 1) return
    } catch { /* Retain the last good slide if the server is unavailable. */ }
    if (run === generation) advance = window.setTimeout(() => void show(1), 30_000)
  }
  function play() {
    slide.replaceChildren()
    order = new PhotoOrder([...shared, ...cards.filter(card => !deleted.has(card.dataset.photo!))])
    void show(0)
  }
  function sleep() {
    clearTimeout(idle)
    display.showModal()
    hint.hidden = false
    hideHint = window.setTimeout(() => { hint.hidden = true }, 1500)
    play()
  }
  function step(direction: -1 | 1) {
    hint.hidden = true
    void show(direction)
  }
  wake.onpointerdown = event => {
    if (!event.isPrimary || event.button !== 0) return
    swipe = event
    wake.setPointerCapture(event.pointerId)
  }
  wake.onpointerup = event => {
    if (event.pointerId !== swipe?.pointerId) return
    const dx = event.clientX - swipe.clientX
    const dy = event.clientY - swipe.clientY
    swipe = undefined
    if (Math.hypot(dx, dy) <= 16) return
    suppressClick = true
    if (Math.abs(dx) >= 48 && Math.abs(dx) > Math.abs(dy)) step(dx < 0 ? 1 : -1)
  }
  wake.onpointercancel = () => { swipe = undefined }
  wake.oncontextmenu = event => event.preventDefault()
  wake.onclick = () => display.close()
  // Escape dismisses only the display, not the expanded page underneath it.
  display.addEventListener('keydown', event => {
    event.stopPropagation()
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault()
      step(event.key === 'ArrowLeft' ? -1 : 1)
    }
  })
  display.addEventListener('close', () => {
    generation++
    clearTimeout(advance)
    clearTimeout(hideHint)
    swipe = undefined
    order = undefined
    slide.replaceChildren()
    activity()
  })

  let hold: number | undefined
  let start: PointerEvent | undefined
  let suppressClick = false
  function cancelHold() {
    start = undefined
    clearTimeout(hold)
  }
  moon.addEventListener('pointerdown', event => {
    if (!event.isPrimary || event.button !== 0) return
    cancelHold()
    start = event
    hold = window.setTimeout(() => {
      suppressClick = true
      manage()
    }, 650)
  })
  moon.addEventListener('pointermove', event => {
    if (!start || event.pointerId !== start.pointerId) return
    if (Math.hypot(event.clientX - start.clientX, event.clientY - start.clientY) > 16) {
      cancelHold()
      suppressClick = true
    }
  })
  for (const name of ['pointerup', 'pointercancel', 'pointerleave']) moon.addEventListener(name, cancelHold)
  moon.oncontextmenu = event => event.preventDefault()
  // Touch browsers can retarget the release click to a dialog control now
  // under the finger. Consume only the click belonging to this hold.
  document.addEventListener('click', event => {
    if (!suppressClick || !event.detail) return
    suppressClick = false
    event.preventDefault()
    event.stopImmediatePropagation()
  }, true)
  moon.onclick = event => {
    if (event.shiftKey) manage()
    else sleep()
  }
  moon.onkeydown = event => {
    if (event.shiftKey && event.key === 'Enter') {
      event.preventDefault()
      if (!event.repeat) manage()
    }
  }

  let idle: number | undefined
  const held = new Set<number>()
  function activity() {
    clearTimeout(idle)
    const minutes = Number(delay.value)
    if (!minutes || document.hidden || display.open || held.size) return
    idle = window.setTimeout(() => {
      if (document.querySelector('dialog[open], [data-subpage]:not([hidden]), [data-task-editor]:not([hidden])')) activity()
      else sleep()
    }, minutes * 60_000)
  }
  document.addEventListener('pointerdown', event => {
    suppressClick = false
    held.add(event.pointerId)
    activity()
  }, true)
  for (const name of ['pointerup', 'pointercancel'] as const) {
    document.addEventListener(name, event => {
      held.delete(event.pointerId)
      activity()
    }, true)
  }
  for (const name of ['pointermove', 'wheel', 'keydown', 'input', 'click', 'close']) {
    document.addEventListener(name, activity, { capture: true, passive: true })
  }
  window.addEventListener('blur', () => {
    cancelHold()
    held.clear()
    activity()
  })
  document.addEventListener('visibilitychange', () => {
    cancelHold()
    held.clear()
    if (display.open) void show(0)
    activity()
  })
  window.addEventListener('storage', event => {
    if (event.key !== key && event.key !== null) return
    const previous = new Set(deleted)
    restore()
    if (!editor.hidden) render()
    if (display.open && (previous.size !== deleted.size || [...deleted].some(id => !previous.has(id)))) play()
    activity()
  })
  restore()
  activity()
}
